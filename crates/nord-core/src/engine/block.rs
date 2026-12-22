//! Block processing of the engine: a frame range is rendered in three stages, and the middle one
//! is seven independent jobs (issue #691; `docs/specs/effects-and-routing.md`, "Block render").
//!
//! 1. **Generate** (`Stage4Engine::generate_frame`): control work and the seven layers, one frame
//!    after the other (Organ B reads Organ A's wheels of the same frame).
//! 2. **FX** ([`FxJob`]): each layer's rack over the whole range. A job borrows one rack, its
//!    signal column and its wet share column and nothing else, so jobs may run in any order.
//! 3. **Mix** (`Stage4Engine::mix_frame`): faders, routing, rotary bus, shared reverb, master.
//!
//! The output is the frame by frame render bit for bit, whatever the block length: morph
//! controllers, tempo, routing and rack settings change only between render calls (MIDI and
//! program loads), so a caller that splits its buffer at an event's frame keeps the event sample
//! accurate. Allocation free; the columns are allocated with the engine.

use super::*;

/// Longest range one pass of the three stages covers; longer buffers are split.
pub const BLOCK_MAX: usize = 64;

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

impl Stage4Engine {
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
        for f in 0..out.len() {
            let raw = self.generate_frame();
            for (column, x) in self.block.layers.iter_mut().zip(raw) {
                column[f] = x;
            }
        }
        for job in self.fx_jobs(out.len()) {
            job.run();
        }
        let ctrl = self.render_controllers();
        for (f, y) in out.iter_mut().enumerate() {
            *y = self.mix_frame(f, &ctrl);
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
                for f in 0..BLOCK_MAX {
                    let raw = e.generate_frame();
                    for (column, x) in e.block.layers.iter_mut().zip(raw) {
                        column[f] = x;
                    }
                }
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
    fn a_job_is_send_so_a_pool_can_run_it() {
        fn send<T: Send>() {}
        send::<FxJob<'_>>();
    }
}
