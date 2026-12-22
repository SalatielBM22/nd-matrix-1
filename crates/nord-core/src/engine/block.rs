//! Block processing of the engine: a frame range is rendered in three stages, and the middle one
//! is seven independent jobs (issue #691; `docs/specs/effects-and-routing.md`, "Block render").
//! The first stage is itself independent jobs (`generate/`).
//!
//! 1. **Generate** (`Stage4Engine::run_generate_stage`): per layer control work and the layers,
//!    each over the whole range (Organ A and B together: B reads A's wheels of the same frame).
//! 2. **FX** ([`FxJob`]): each layer's rack over the whole range. A job borrows one rack, its
//!    signal column and its wet share column and nothing else, so jobs may run in any order.
//! 3. **Mix** (`Stage4Engine::mix_frame`): faders, routing, rotary bus, shared reverb, master.
//!
//! The output is the frame by frame render bit for bit, whatever the block length: morph
//! controllers, tempo, routing and rack settings change only between render calls (MIDI and
//! program loads), so a caller that splits its buffer at an event's frame keeps the event sample
//! accurate. Allocation free; the columns are allocated with the engine.
//!
//! With an [`FxPool`] set ([`Stage4Engine::set_fx_pool`]) the jobs of the first and of the second
//! stage run on several cores, one fork/join per stage; a job only borrows its own layers or rack
//! and columns, so the output does not change (`docs/specs/fx-worker-pool.md`).

use super::*;
use crate::fx_pool::FxPool;
use std::sync::Arc;

/// Longest range one pass of the three stages covers; longer buffers are split.
pub const BLOCK_MAX: usize = 64;
/// Shorter ranges (a host splitting at MIDI events) run their jobs on the calling thread: waking
/// the workers would cost about as much as it saves. The generate and the FX stage share it.
/// ASSUMED: one rack or one synth layer takes about 2 us per frame, so 32 frames are some 60 us of
/// work per job against a wake-up of some 10 us. Only affects timing, never the output.
pub(super) const MIN_PARALLEL_FRAMES: usize = 32;

/// The seven layer signal columns (layer output in, rack output after the FX stage) and the wet
/// share of each rack per frame.
#[derive(Debug, Clone)]
pub(super) struct BlockScratch {
    pub(super) layers: [[[f32; 2]; BLOCK_MAX]; 7],
    pub(super) wet_share: [[f32; BLOCK_MAX]; 7],
}

impl Default for BlockScratch {
    fn default() -> Self {
        Self {
            layers: [[[0.0; 2]; BLOCK_MAX]; 7],
            wet_share: [[0.0; BLOCK_MAX]; 7],
        }
    }
}

/// One layer's rack over one block.
#[derive(Debug)]
pub struct FxJob<'a> {
    pub chain: &'a mut LayerFxChain,
    /// The layer's frames; [`FxJob::run`] replaces them with the rack's output.
    pub io: &'a mut [[f32; 2]],
    /// Written by [`FxJob::run`]: [`LayerFxChain::wet_share`] after each frame.
    pub wet_share: &'a mut [f32],
    /// Morph controllers and tempo, constant over the block.
    pub ctrl: MorphControllers,
    pub bpm: f32,
}

impl FxJob<'_> {
    /// Runs the rack. Allocation free, touches only what the job borrows.
    pub fn run(self) {
        for (frame, share) in self.io.iter_mut().zip(self.wet_share) {
            self.chain.apply_morph(&self.ctrl);
            *frame = self.chain.process_frame_with_bpm(*frame, self.bpm);
            *share = self.chain.wet_share();
        }
    }
}

/// Runs the job in a pool slot (the pool hands out `&mut`, [`FxJob::run`] consumes).
fn run_slot(job: &mut Option<FxJob<'_>>) {
    if let Some(job) = job.take() {
        job.run();
    }
}

impl Stage4Engine {
    /// Runs the layer and FX jobs of the block renderers on `pool`, or on the calling thread again with
    /// `None`. Call it off the audio thread: dropping the last owner of a pool joins its threads.
    /// The output does not change either way.
    pub fn set_fx_pool(&mut self, pool: Option<Arc<FxPool>>) {
        self.fx_pool = pool;
    }

    /// Worker threads the jobs run on besides the caller; `0` without a pool.
    pub fn fx_workers(&self) -> usize {
        self.fx_pool.as_ref().map_or(0, |p| p.workers())
    }

    /// Renders `frames` frames of the four outputs and hands each to `write` with its index, in
    /// order. The same as calling [`Self::render_frame_multi`] `frames` times, bit for bit, and
    /// like it without the per-block control work of [`Self::process_block`]. Allocation free.
    pub fn render_frames(&mut self, frames: usize, mut write: impl FnMut(usize, [f32; 4])) {
        let mut out = [[0.0; 4]; BLOCK_MAX];
        let mut at = 0;
        while at < frames {
            let n = (frames - at).min(BLOCK_MAX);
            self.render_chunk(&mut out[..n]);
            for (i, f) in out[..n].iter().enumerate() {
                write(at + i, *f);
            }
            at += n;
        }
    }

    /// The FX stage of a range of `frames`: on the pool when there is one and it is worth it.
    fn run_fx_stage(&mut self, frames: usize) {
        // A second handle so the jobs can borrow the engine (a count, no allocation); the engine
        // keeps its own, so a panicking job never leaves the workers to be joined here.
        let pool = self.fx_pool.clone();
        match &pool {
            Some(pool) if frames >= MIN_PARALLEL_FRAMES => {
                let mut jobs = self.fx_jobs(frames);
                let mut slots: [Option<FxJob<'_>>; 7] = std::array::from_fn(|_| jobs.next());
                if !pool.run(&mut slots, run_slot) {
                    // Another engine holds the workers: this range runs on one core.
                    slots.iter_mut().for_each(run_slot);
                }
            }
            _ => self.fx_jobs(frames).for_each(FxJob::run),
        }
    }

    /// The morph controllers the render uses (opt-in firmware weights `v / 128`, D159; the default
    /// keeps `v / 127`).
    pub(super) fn render_controllers(&self) -> MorphControllers {
        if self.firmware_morph {
            self.morph_controllers.firmware_weighted()
        } else {
            self.morph_controllers
        }
    }

    /// The seven rack jobs for the first `frames` of the columns, in layer order.
    pub(super) fn fx_jobs(&mut self, frames: usize) -> impl Iterator<Item = FxJob<'_>> {
        let ctrl = self.render_controllers();
        let bpm = self.master_clock.bpm;
        let BlockScratch { layers, wet_share } = &mut *self.block;
        self.fx_chains
            .iter_mut()
            .zip(layers)
            .zip(wet_share)
            .map(move |((chain, io), share)| FxJob {
                chain,
                io: &mut io[..frames],
                wet_share: &mut share[..frames],
                ctrl,
                bpm,
            })
    }

    /// One pass of the three stages over `out`, at most [`BLOCK_MAX`] frames.
    pub(super) fn render_chunk(&mut self, out: &mut [[f32; 4]]) {
        self.run_generate_stage(out.len());
        self.run_fx_stage(out.len());
        let ctrl = self.render_controllers();
        for (f, y) in out.iter_mut().enumerate() {
            *y = self.mix_frame(f, &ctrl);
        }
    }
}

impl Stage4Engine {
    /// Harness entry for same-input FX comparisons (`fx_same_input`): `input` replaces the source
    /// of rack `layer`, the other layers are silent, and the racks and the mix stage run as in a
    /// render. `input` and `out` have the same length. No notes, no allocation.
    pub fn render_layer_input(&mut self, layer: usize, input: &[[f32; 2]], out: &mut [[f32; 4]]) {
        for (x, y) in input.chunks(BLOCK_MAX).zip(out.chunks_mut(BLOCK_MAX)) {
            let n = x.len().min(y.len());
            for column in &mut self.block.layers {
                column[..n].fill([0.0; 2]);
            }
            self.block.layers[layer][..n].copy_from_slice(&x[..n]);
            self.run_fx_stage(n);
            let ctrl = self.render_controllers();
            for (f, frame) in y.iter_mut().take(n).enumerate() {
                *frame = self.mix_frame(f, &ctrl);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Scenario;
    use crate::midi::cc;

    /// A busy engine: notes on every layer, a morph, the shared reverb and a rack on the rotary.
    fn busy() -> Stage4Engine {
        let mut e = Scenario::Worst.engine(48_000.0);
        e.handle_midi(MidiEvent::ControlChange {
            channel: 0,
            controller: cc::MOD_WHEEL,
            value: 90,
        });
        e.fx_chains[2].amp_cabinet = AmpCabinet::ToRotary;
        e.fx_chains[0].morph.reverb_amount.delta_wheel = 0.4;
        e
    }

    /// Renders `frames`, switching a rack off and on on the way (its 5 ms ramp crosses blocks).
    fn render(block: usize, frames: usize) -> Vec<[u32; 4]> {
        let mut e = busy();
        let mut out = vec![[0.0f32; 4]; frames];
        let (first, rest) = out.split_at_mut(frames / 3);
        for chunk in first.chunks_mut(block) {
            e.render_chunk(chunk);
        }
        e.fx_chains[4].bypass = true;
        for chunk in rest.chunks_mut(block) {
            e.render_chunk(chunk);
        }
        out.iter().map(|f| f.map(f32::to_bits)).collect()
    }

    #[test]
    fn every_block_length_renders_the_frame_by_frame_output_bit_for_bit() {
        let want = render(1, 1200);
        assert!(want.iter().any(|f| f[0] != 0), "the engine sounds");
        for block in [2, 3, 4, 5, 17, 63, BLOCK_MAX] {
            let got = render(block, 1200);
            assert_eq!(
                got.iter().zip(&want).position(|(a, b)| a != b),
                None,
                "{block}"
            );
        }
    }

    #[test]
    fn jobs_run_in_any_order_and_touch_only_their_own_rack() {
        let run = |reverse: bool| {
            let mut e = busy();
            let mut out = Vec::new();
            for _ in 0..8 {
                e.run_generate_stage(BLOCK_MAX);
                let mut jobs: Vec<_> = e.fx_jobs(BLOCK_MAX).collect();
                if reverse {
                    jobs.reverse();
                }
                jobs.into_iter().for_each(FxJob::run);
                let ctrl = e.render_controllers();
                out.extend((0..BLOCK_MAX).map(|f| e.mix_frame(f, &ctrl).map(f32::to_bits)));
            }
            out
        };
        assert_eq!(run(false), run(true));
    }

    #[test]
    fn a_pool_renders_the_one_core_output_bit_for_bit() {
        let _flush = crate::flush_denormals::FlushDenormals::enable();
        let pool = Arc::new(FxPool::new(3, || {}).expect("threads start"));
        let render = |pool: Option<Arc<FxPool>>| {
            let mut e = busy();
            e.fx_sharing.reverb_global = Some(1);
            e.apply_fx_sharing();
            e.fx_chains[3].bypass = true;
            e.set_fx_pool(pool);
            let mut out = Vec::new();
            for len in [128, 31, 32, 300, 1, 0, BLOCK_MAX, 77] {
                e.render_frames(len, |_, f| out.push(f.map(f32::to_bits)));
            }
            out
        };
        let want = render(None);
        assert!(want.iter().any(|f| f[0] != 0), "the engine sounds");
        assert!(render(Some(pool.clone())) == want, "pooled output differs");
        let mut e = Stage4Engine::new(48_000.0);
        e.set_fx_pool(Some(pool));
        assert_eq!(e.fx_workers(), 3);
        e.set_fx_pool(None);
        assert_eq!(e.fx_workers(), 0);
    }

    #[test]
    fn a_panic_in_either_stage_leaves_the_engine_its_pool() {
        let pool = Arc::new(FxPool::new(1, || {}).expect("threads start"));
        let mut e = busy();
        e.set_fx_pool(Some(pool));
        let stages: [fn(&mut Stage4Engine, usize); 2] =
            [Stage4Engine::run_generate_stage, Stage4Engine::run_fx_stage];
        for stage in stages {
            // A range longer than the columns panics while the jobs are built.
            let run = std::panic::AssertUnwindSafe(|| stage(&mut e, BLOCK_MAX + 1));
            assert!(std::panic::catch_unwind(run).is_err());
            assert_eq!(e.fx_workers(), 1);
        }
    }

    #[test]
    fn a_job_is_send_so_a_pool_can_run_it() {
        fn send<T: Send>() {}
        send::<FxJob<'_>>();
    }

    #[test]
    fn a_layer_input_runs_through_its_rack_and_the_mix() {
        let input: Vec<[f32; 2]> = (0..300)
            .map(|i| [(i as f32 * 0.1).sin() * 0.1; 2])
            .collect();
        let render = |scale: f32, reverb: f32| {
            let mut e = Stage4Engine::new(48_000.0);
            e.fx_chains[4].reverb_mix = reverb;
            let scaled: Vec<[f32; 2]> = input.iter().map(|x| [x[0] * scale; 2]).collect();
            let mut out = vec![[0.0f32; 4]; input.len()];
            e.render_layer_input(4, &scaled, &mut out);
            out
        };
        let (one, two) = (render(1.0, 0.0), render(2.0, 0.0));
        assert!(one.iter().any(|f| f[0] != 0.0), "the input reaches the mix");
        for (a, b) in one.iter().zip(&two) {
            assert!((2.0 * a[0] - b[0]).abs() < 1e-6, "a dry rack is linear");
        }
        assert_ne!(render(1.0, 0.5), one, "the rack is in the path");
    }
}
